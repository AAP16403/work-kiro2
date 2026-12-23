//! Projection, shading and culled drawing for model meshes. Models rotate in
//! world space and are projected through the isometric arena camera.
use std::cell::RefCell;
use std::sync::OnceLock;

use crate::render::sdf::{linear_rgba_f, mix_rgb, SdfBatch};
use crate::sim::config::{ISO_SCALE_X, ISO_SCALE_Y};
use crate::sim::math::Vec2;

use super::geom::*;

#[derive(Clone, Copy)]
pub(crate) struct ProjectedFace {
    pub(crate) points: [[f32; 2]; 3],
    pub(crate) depth: f32,
    pub(crate) color: [u8; 3],
    /// Index into the seam scratch, or `NO_SEAM`.
    seam: u32,
}

const NO_SEAM: u32 = u32::MAX;

thread_local! {
    static FACE_SCRATCH: RefCell<Vec<ProjectedFace>> = RefCell::new(Vec::with_capacity(768));
    static SEAM_SCRATCH: RefCell<Vec<[[f32; 2]; 2]>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn rotate_model(mut v: V3, pitch: f32, roll: f32, yaw: f32) -> V3 {
    let (sy, cy) = yaw.sin_cos();
    v = V3::new(v.x * cy - v.y * sy, v.x * sy + v.y * cy, v.z);
    let (sp, cp) = pitch.sin_cos();
    let (sr, cr) = roll.sin_cos();
    v = V3::new(v.x * cp + v.z * sp, v.y, -v.x * sp + v.z * cp);
    V3::new(v.x, v.y * cr - v.z * sr, v.y * sr + v.z * cr)
}

pub(crate) fn rotate_world_model(mut v: V3, pitch: f32, roll: f32, yaw: f32) -> V3 {
    let (sr, cr) = roll.sin_cos();
    v = V3::new(v.x, v.y * cr - v.z * sr, v.y * sr + v.z * cr);
    let (sp, cp) = pitch.sin_cos();
    v = V3::new(v.x * cp + v.z * sp, v.y, -v.x * sp + v.z * cp);
    let (sy, cy) = yaw.sin_cos();
    V3::new(v.x * cy - v.y * sy, v.x * sy + v.y * cy, v.z)
}

pub(crate) fn screen_basis(facing: Vec2) -> ([f32; 2], [f32; 2]) {
    let f = if facing.length_squared() > 1e-5 {
        facing.normalized()
    } else {
        Vec2::new(1.0, 0.0)
    };
    let sx = (f.x - f.y) * ISO_SCALE_X;
    let sy = (f.x + f.y) * ISO_SCALE_Y;
    let len = sx.hypot(sy).max(1e-5);
    let forward = [sx / len, sy / len];
    (forward, [forward[1], -forward[0]])
}

#[allow(dead_code)]
pub(crate) fn project(
    v: V3,
    cx: f32,
    cy: f32,
    forward: [f32; 2],
    right: [f32; 2],
    scale: f32,
) -> [f32; 2] {
    [
        cx + (forward[0] * v.x + right[0] * v.y) * scale,
        cy + (forward[1] * v.x + right[1] * v.y) * scale + v.z * scale * 0.82,
    ]
}

pub(crate) fn project_world_iso(v: V3, cx: f32, cy: f32, scale: f32) -> [f32; 2] {
    [
        cx + (v.x - v.y) * ISO_SCALE_X * scale,
        cy + (v.x + v.y) * ISO_SCALE_Y * scale + v.z * scale * 0.82,
    ]
}

/// Pre-normalized key light from the upper left of the screen.
const KEY_LIGHT: V3 = V3::new(-0.636, 0.141, 0.759);
/// Cool fill from the lower right.
const FILL_LIGHT: V3 = V3::new(0.700, -0.700, 0.141);
/// Back light (upper right, away from the camera) that decides where rims land.
const BACK_LIGHT: V3 = V3::new(0.720, 0.130, 0.682);

/// Four value plateaus with short ramps between them, so curved hulls step
/// cleanly instead of checkering facet by facet. Indexed by key light -1..1.
fn value_steps() -> &'static [f32; 128] {
    static STEPS: OnceLock<[f32; 128]> = OnceLock::new();
    STEPS.get_or_init(|| {
        std::array::from_fn(|i| {
            let key = i as f32 / 63.5 - 1.0;
            let ramp = |from: f32| {
                let t = ((key - from) / 0.16).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            };
            0.60 + 0.20 * ramp(-0.06) + 0.22 * ramp(0.34) + 0.15 * ramp(0.66)
        })
    })
}

/// Stylised shading: a few clean value steps, cool shadows, a coloured rim,
/// a tight specular on armour and unlit emitters.
#[allow(clippy::too_many_arguments)]
fn shade_face(
    base: [u8; 3],
    material: Material,
    step: f32,
    key: f32,
    fill: f32,
    half: f32,
    rim: f32,
    height: f32,
    rim_color: [u8; 3],
) -> [u8; 3] {
    if matches!(material, Material::Glow | Material::Eye | Material::Core) {
        let lift = 0.86 + key.max(0.0) * 0.26;
        return [
            (base[0] as f32 * lift).min(255.0) as u8,
            (base[1] as f32 * lift).min(255.0) as u8,
            (base[2] as f32 * lift).min(255.0) as u8,
        ];
    }
    let floor = if matches!(material, Material::Accent) {
        0.82
    } else {
        0.0
    };
    let light = f32::max(step, floor) * (0.74 + 0.26 * height);
    // Shadows drift toward blue so dark hulls stay readable on the dark floor.
    let shadow = (1.0 - step).max(0.0);
    let cool = fill.max(0.0) * if matches!(material, Material::Dark) { 14.0 } else { 34.0 };
    let mut out = [
        base[0] as f32 * light * (1.0 - shadow * 0.18) + cool * 0.3,
        base[1] as f32 * light + cool * 0.6,
        base[2] as f32 * light * (1.0 + shadow * 0.22) + cool + shadow * 10.0,
    ];
    if matches!(material, Material::Shell | Material::ShellLight | Material::Bone) && half > 0.93 {
        let spec = ((half - 0.93) * 14.0).min(1.0) * 52.0;
        for channel in &mut out {
            *channel += spec;
        }
    }
    // Keep lit armour under the bloom threshold.
    let mut out = out.map(|c| c.clamp(0.0, 236.0) as u8);
    if rim > 0.0 {
        let strength = if matches!(material, Material::Dark) { 0.45 } else { 0.85 };
        out = mix_rgb(out, rim_color, (0.35 + rim * 0.65) * strength);
    }
    out
}

/// Push a projected triangle's corners outward by `px` from its centroid.
#[inline]
fn grow_triangle(points: [[f32; 2]; 3], px: f32) -> [[f32; 2]; 3] {
    if px <= 0.0 {
        return points;
    }
    let cx = (points[0][0] + points[1][0] + points[2][0]) / 3.0;
    let cy = (points[0][1] + points[1][1] + points[2][1]) / 3.0;
    points.map(|[x, y]| {
        let (dx, dy) = (x - cx, y - cy);
        let k = px / (dx * dx + dy * dy).sqrt().max(1.0);
        [x + dx * k, y + dy * k]
    })
}

/// Where the model-space crack field crosses a face, if it does. Neighbouring
/// faces share the crossing points, so the segments join into seams.
fn crack_segment(face: &Face) -> Option<(V3, V3)> {
    let field = |p: V3| (p.y * 0.19 + (p.x * 0.23).sin() * 1.3 + (p.z * 0.31).sin() * 0.9).sin();
    let gate = (face.a.x * 0.11 - face.a.z * 0.17 + face.a.y * 0.07).sin();
    if gate < 0.62 {
        return None;
    }
    let corners = [face.a, face.b, face.c];
    let values = corners.map(field);
    let mut hits = [V3::ZERO; 2];
    let mut count = 0;
    for i in 0..3 {
        let j = (i + 1) % 3;
        if (values[i] > 0.0) != (values[j] > 0.0) && count < 2 {
            let t = values[i] / (values[i] - values[j]);
            hits[count] = corners[i] + (corners[j] - corners[i]) * t;
            count += 1;
        }
    }
    (count == 2).then_some((hits[0], hits[1]))
}

#[inline]
pub(crate) fn projected_triangle_is_stable(points: [[f32; 2]; 3]) -> bool {
    let ab_x = points[1][0] - points[0][0];
    let ab_y = points[1][1] - points[0][1];
    let bc_x = points[2][0] - points[1][0];
    let bc_y = points[2][1] - points[1][1];
    let ac_x = points[2][0] - points[0][0];
    let ac_y = points[2][1] - points[0][1];
    let max_e2 = (ab_x * ab_x + ab_y * ab_y)
        .max(bc_x * bc_x + bc_y * bc_y)
        .max(ac_x * ac_x + ac_y * ac_y);
    if !max_e2.is_finite() || max_e2 < 0.25 {
        return false;
    }
    let twice_area = ab_x * ac_y - ab_y * ac_x;
    // Edge-on mesh facets can be many pixels long while being less than a
    // pixel tall. The triangle shader already antialiases the true edge, so
    // discard faces whose projected altitude is below a quarter pixel.
    twice_area.is_finite() && (twice_area * twice_area) >= 0.0625 * max_e2
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_world_mesh_culled(
    mesh: &Mesh,
    alpha: &mut SdfBatch,
    center: [f32; 2],
    facing: Vec2,
    scale: f32,
    pitch: f32,
    roll: f32,
    yaw: f32,
    colors: &[[u8; 3]; 8],
    opacity: f32,
) {
    draw_meshes_combined(
        &[mesh],
        alpha,
        center,
        facing,
        scale,
        pitch,
        roll,
        yaw,
        colors,
        opacity,
        true,
        true,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_meshes_combined(
    meshes: &[&Mesh],
    alpha: &mut SdfBatch,
    center: [f32; 2],
    facing: Vec2,
    scale: f32,
    pitch: f32,
    roll: f32,
    yaw: f32,
    colors: &[[u8; 3]; 8],
    opacity: f32,
    cull_backfaces: bool,
    world_iso: bool,
) {
    draw_meshes_cracked(
        meshes,
        alpha,
        center,
        facing,
        scale,
        pitch,
        roll,
        yaw,
        colors,
        opacity,
        cull_backfaces,
        world_iso,
        0.0,
    );
}

/// [`draw_meshes_combined`] plus `crack` (0..1): hot seams split the armour
/// plates. They are emitted with their face, so nearer plates still hide them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_meshes_cracked(
    meshes: &[&Mesh],
    alpha: &mut SdfBatch,
    center: [f32; 2],
    facing: Vec2,
    scale: f32,
    pitch: f32,
    roll: f32,
    yaw: f32,
    colors: &[[u8; 3]; 8],
    opacity: f32,
    cull_backfaces: bool,
    world_iso: bool,
    crack: f32,
) {
    if opacity <= 0.005 || scale <= 0.005 {
        return;
    }
    let (forward, right) = screen_basis(facing);
    // In our isometric projection:
    // screen_x = (x - y) * ISO_SCALE_X
    // screen_y = (x + y) * ISO_SCALE_Y + z * 0.82
    // Objects at smaller (x + y) and larger +z are closer to the elevated viewer!
    // Therefore the ray FROM the camera INTO the scene is (+1, +1, -2*ISO_SCALE_Y/0.82).
    // Larger `dot(camera_ray)` = deeper/farther away (drawn first); smaller `dot` = closer (drawn on top).
    let camera_ray = if world_iso {
        V3::new(1.0, 1.0, -(2.0 * ISO_SCALE_Y / 0.82)).normalized()
    } else {
        V3::new(
            0.82 * right[0],
            -0.82 * forward[0],
            forward[0] * right[1] - right[0] * forward[1],
        )
        .normalized()
    };
    // Build the exact orthogonal 3x3 rotation basis ONCE per model call and
    // transpose every view/light vector into model space. That replaces dozens
    // of per-face trig + normal-normalization calls with pure dot products.
    let (col_x, col_y, col_z) = if world_iso {
        (
            rotate_world_model(V3::new(1.0, 0.0, 0.0), pitch, roll, yaw),
            rotate_world_model(V3::new(0.0, 1.0, 0.0), pitch, roll, yaw),
            rotate_world_model(V3::new(0.0, 0.0, 1.0), pitch, roll, yaw),
        )
    } else {
        (
            rotate_model(V3::new(1.0, 0.0, 0.0), pitch, roll, yaw),
            rotate_model(V3::new(0.0, 1.0, 0.0), pitch, roll, yaw),
            rotate_model(V3::new(0.0, 0.0, 1.0), pitch, roll, yaw),
        )
    };
    let m_t = |w: V3| V3::new(col_x.dot(w), col_y.dot(w), col_z.dot(w));
    let (wx, wy) = if world_iso {
        (
            V3::new(ISO_SCALE_X * scale, -ISO_SCALE_X * scale, 0.0),
            V3::new(ISO_SCALE_Y * scale, ISO_SCALE_Y * scale, 0.82 * scale),
        )
    } else {
        (
            V3::new(forward[0] * scale, right[0] * scale, 0.0),
            V3::new(forward[1] * scale, right[1] * scale, 0.82 * scale),
        )
    };
    let proj_x = m_t(wx);
    let proj_y = m_t(wy);
    let depth_m = m_t(camera_ray * (scale / 3.0));
    let cam_m = m_t(camera_ray * -1.0);
    let key_m = m_t(KEY_LIGHT);
    let fill_m = m_t(FILL_LIGHT);
    let back_m = m_t(BACK_LIGHT);
    let view = if world_iso {
        camera_ray * -1.0
    } else {
        V3::new(0.0, 0.0, 1.0)
    };
    let view_m = m_t(view);
    let half_m = m_t((KEY_LIGHT + view).normalized());
    // Height range of this pose, for the ground-contact darkening.
    let (mut z_min, mut z_max) = (f32::MAX, f32::MIN);
    for mesh in meshes {
        for face in &mesh.faces {
            z_min = z_min.min(face.a.z);
            z_max = z_max.max(face.a.z);
        }
    }
    let z_inv = 1.0 / (z_max - z_min).max(1.0);
    let rim_color = mix_rgb(colors[Material::Glow as usize], [255, 255, 255], 0.22);
    // Triangles are antialiased one by one; a small overlap keeps the floor
    // from showing through shared edges. Translucent models must not overlap.
    let grow = if opacity > 0.92 { 0.55 } else { 0.0 };
    let cx = center[0];
    let cy = center[1];

    let steps = value_steps();
    FACE_SCRATCH.with(|scratch| SEAM_SCRATCH.with(|seam_scratch| {
        let mut projected = scratch.borrow_mut();
        let mut seams = seam_scratch.borrow_mut();
        projected.clear();
        seams.clear();
        for mesh in meshes {
            for face in &mesh.faces {
                if cull_backfaces && face.normal.dot(cam_m) <= 0.0 {
                    continue;
                }
                let pa = [cx + face.a.dot(proj_x), cy + face.a.dot(proj_y)];
                let pb = [cx + face.b.dot(proj_x), cy + face.b.dot(proj_y)];
                let pc = [cx + face.c.dot(proj_x), cy + face.c.dot(proj_y)];
                if !projected_triangle_is_stable([pa, pb, pc]) {
                    continue;
                }
                // Thin two-sided plates are lit on whichever side is visible.
                let facing_view = face.normal.dot(view_m);
                let n = if facing_view < 0.0 {
                    face.normal * -1.0
                } else {
                    face.normal
                };
                let z = (face.a.z + face.b.z + face.c.z) / 3.0;
                let color = shade_face(
                    colors[face.material as usize],
                    face.material,
                    steps[((n.dot(key_m) + 1.0) * 63.5) as usize & 127],
                    n.dot(key_m),
                    n.dot(fill_m),
                    n.dot(half_m),
                    // Silhouette-facing, on the side away from the key light.
                    if facing_view.abs() < 0.42 && n.dot(back_m) > 0.12 {
                        1.0 - facing_view.abs() / 0.42
                    } else {
                        0.0
                    },
                    ((z - z_min) * z_inv).clamp(0.0, 1.0),
                    rim_color,
                );
                let mut seam = NO_SEAM;
                if crack > 0.0 && matches!(face.material, Material::Shell | Material::ShellLight) {
                    if let Some((p, q)) = crack_segment(face) {
                        seam = seams.len() as u32;
                        seams.push([
                            [cx + p.dot(proj_x), cy + p.dot(proj_y)],
                            [cx + q.dot(proj_x), cy + q.dot(proj_y)],
                        ]);
                    }
                }
                projected.push(ProjectedFace {
                    points: grow_triangle([pa, pb, pc], grow),
                    depth: (face.a + face.b + face.c).dot(depth_m) + face.bias * scale,
                    color,
                    seam,
                });
            }
        }
        // Sort along the projection camera ray so front plates sit over the hull correctly.
        projected.sort_unstable_by(|a, b| b.depth.total_cmp(&a.depth));
        alpha.instances.reserve(projected.len());
        for face in projected.iter() {
            // Keep the actual projected triangle boundaries. SDF coverage
            // already antialiases edges; do not expand narrow facets.
            alpha.triangle(
                face.points[0],
                face.points[1],
                face.points[2],
                linear_rgba_f(face.color, opacity, 1.0),
            );
            if face.seam != NO_SEAM {
                let [p, q] = seams[face.seam as usize];
                alpha.line(
                    p[0],
                    p[1],
                    q[0],
                    q[1],
                    (0.9 * scale).clamp(1.0, 1.7),
                    linear_rgba_f([255, 120, 52], opacity * crack, 1.55),
                );
            }
        }
    }));
}
