//! Spinning 3D `Mesh` icons for pickups, weapons, boss rewards, relics,
//! mutators, arena shapes, events, achievement medallions, and the title crest.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, FRAC_PI_8, TAU};
use std::sync::OnceLock;

use crate::render::icons::IconId;
use crate::render::sdf::{linear_rgba_f, mix_rgb, SdfBatch};
use crate::sim::math::Vec2;
use crate::sim::skins::Palette;

use super::geom::*;
use super::pod_mesh;
use super::project::*;

fn poly_circle(n: usize, r: f32, rot: f32) -> Vec<(f32, f32)> {
    (0..n)
        .map(|i| {
            let a = rot + TAU * i as f32 / n as f32;
            (a.cos() * r, a.sin() * r)
        })
        .collect()
}

fn append_box(mesh: &mut Mesh, c: V3, hx: f32, hy: f32, hz: f32, mat: Material) {
    let outline = [
        (c.x - hx, c.y - hy),
        (c.x + hx, c.y - hy),
        (c.x + hx, c.y + hy),
        (c.x - hx, c.y + hy),
    ];
    extruded_plate(mesh, &outline, c.z - hz, c.z + hz, mat, mat);
}

fn append_oct_medallion(mesh: &mut Mesh) {
    let outline = poly_circle(8, 0.86, FRAC_PI_8);
    extruded_plate(
        mesh,
        &outline,
        -0.10,
        0.10,
        Material::ShellLight,
        Material::Dark,
    );
    mesh.torus(
        V3::new(0.0, 0.0, 0.06),
        0.80,
        0.055,
        8,
        5,
        2,
        Material::Core,
    );
}

fn append_scaled_mesh(dst: &mut Mesh, src: &Mesh, scale: f32, offset: V3) {
    for face in &src.faces {
        dst.tri(
            face.a * scale + offset,
            face.b * scale + offset,
            face.c * scale + offset,
            face.material,
        );
    }
}

fn build_title_crest() -> Mesh {
    let mut m = Mesh::default();
    // Reuse the actual player pod mesh scaled down at the core of twin gimbal rings.
    append_scaled_mesh(&mut m, &pod_mesh().mesh, 0.028, V3::ZERO);
    m.torus_oriented(
        V3::ZERO,
        0.96,
        0.048,
        20,
        5,
        V3::new(0.55, -0.35, 0.76),
        0.0,
        Material::Accent,
    );
    m.torus_oriented(
        V3::ZERO,
        0.96,
        0.044,
        20,
        5,
        V3::new(-0.52, 0.42, 0.74),
        0.4,
        Material::Glow,
    );
    crystal_xz(
        &mut m,
        V3::new(0.95, 0.10, 0.24),
        0.13,
        0.18,
        0.13,
        1.0,
        0.0,
        Material::Core,
        Material::Glow,
    );
    m
}

fn build_pu_heal() -> Mesh {
    let mut m = Mesh::default();
    let (s, l) = (0.23_f32, 0.68_f32);
    let outline = [
        (-s, l),
        (s, l),
        (s, s),
        (l, s),
        (l, -s),
        (s, -s),
        (s, -l),
        (-s, -l),
        (-s, -s),
        (-l, -s),
        (-l, s),
        (-s, s),
    ];
    extruded_xz_plate(
        &mut m,
        &outline,
        -0.15,
        0.15,
        Material::ShellLight,
        Material::Shell,
        Material::Dark,
    );
    m.ellipsoid(V3::ZERO, V3::new(0.18, 0.22, 0.18), 8, 5, Material::Core);
    m.torus_oriented(
        V3::ZERO,
        0.88,
        0.042,
        18,
        5,
        V3::new(0.35, 0.25, 0.9),
        0.0,
        Material::Glow,
    );
    m
}

fn build_pu_shield() -> Mesh {
    let mut m = Mesh::default();
    let pts = [
        (0.0, 0.78),
        (0.62, 0.50),
        (0.54, -0.16),
        (0.0, -0.78),
        (-0.54, -0.16),
        (-0.62, 0.50),
    ];
    extruded_xz_plate(
        &mut m,
        &pts,
        -0.14,
        0.14,
        Material::ShellLight,
        Material::Shell,
        Material::Dark,
    );
    append_box(
        &mut m,
        V3::new(0.0, -0.16, 0.02),
        0.08,
        0.06,
        0.48,
        Material::Core,
    );
    append_box(
        &mut m,
        V3::new(0.0, -0.16, 0.12),
        0.34,
        0.06,
        0.08,
        Material::Core,
    );
    m.torus_oriented(
        V3::ZERO,
        0.90,
        0.04,
        16,
        4,
        V3::new(-0.35, 0.25, 0.9),
        0.0,
        Material::Accent,
    );
    m
}

fn build_pu_damage() -> Mesh {
    let mut m = Mesh::default();
    tapered_rod(
        &mut m,
        V3::new(0.0, 0.0, -0.12),
        V3::new(0.0, 0.0, 0.88),
        0.42,
        0.02,
        4,
        Material::ShellLight,
    );
    tapered_rod(
        &mut m,
        V3::new(0.0, 0.0, -0.68),
        V3::new(0.0, 0.0, -0.12),
        0.16,
        0.24,
        6,
        Material::Shell,
    );
    append_box(
        &mut m,
        V3::new(0.0, 0.0, -0.14),
        0.56,
        0.14,
        0.10,
        Material::Core,
    );
    m.torus_oriented(
        V3::new(0.0, 0.0, -0.14),
        0.64,
        0.055,
        14,
        5,
        V3::new(0.24, 0.15, 0.96),
        0.0,
        Material::Accent,
    );
    m
}

fn build_pu_speed() -> Mesh {
    let mut m = Mesh::default();
    extruded_plate(
        &mut m,
        &[(0.72, 0.0), (-0.18, 0.56), (0.10, 0.0), (-0.18, -0.56)],
        -0.10,
        0.10,
        Material::ShellLight,
        Material::Shell,
    );
    extruded_plate(
        &mut m,
        &[(0.15, 0.0), (-0.65, 0.46), (-0.40, 0.0), (-0.65, -0.46)],
        -0.13,
        0.13,
        Material::Core,
        Material::Accent,
    );
    tapered_rod(
        &mut m,
        V3::new(-0.45, 0.0, 0.0),
        V3::new(-0.88, 0.0, 0.0),
        0.13,
        0.04,
        8,
        Material::Glow,
    );
    m
}

fn build_pu_firerate() -> Mesh {
    let mut m = Mesh::default();
    for (x, h) in [(-0.32_f32, 0.52_f32), (0.0, 0.74), (0.32, 0.52)] {
        tapered_rod(
            &mut m,
            V3::new(x, 0.0, -0.48),
            V3::new(x, 0.0, h * 0.75),
            0.09,
            0.08,
            8,
            Material::Shell,
        );
        m.ellipsoid(
            V3::new(x, 0.0, h * 0.86),
            V3::new(0.10, 0.10, 0.10),
            6,
            4,
            Material::Core,
        );
    }
    m.cylinder_z(V3::ZERO, 0.44, -0.56, -0.32, 10, Material::Dark);
    m
}

fn build_pu_boost() -> Mesh {
    let mut m = Mesh::default();
    m.torus_oriented(
        V3::new(-0.28, 0.0, 0.0),
        0.34,
        0.085,
        14,
        6,
        V3::new(0.18, 0.0, 0.98),
        0.0,
        Material::Accent,
    );
    m.torus_oriented(
        V3::new(0.28, 0.0, 0.0),
        0.34,
        0.085,
        14,
        6,
        V3::new(-0.18, 0.0, 0.98),
        0.0,
        Material::Glow,
    );
    crystal_xz(
        &mut m,
        V3::ZERO,
        0.20,
        0.38,
        0.20,
        1.0,
        0.0,
        Material::Core,
        Material::Glow,
    );
    m
}

fn build_pu_weapon() -> Mesh {
    let mut m = Mesh::default();
    append_box(
        &mut m,
        V3::new(-0.12, 0.0, 0.0),
        0.42,
        0.26,
        0.22,
        Material::Dark,
    );
    for side in [-0.13_f32, 0.13] {
        tapered_rod(
            &mut m,
            V3::new(0.10, side, 0.04),
            V3::new(0.85, side, 0.04),
            0.08,
            0.07,
            8,
            Material::Shell,
        );
    }
    tapered_rod(
        &mut m,
        V3::new(-0.20, 0.0, -0.30),
        V3::new(-0.20, 0.0, -0.10),
        0.34,
        0.26,
        10,
        Material::Accent,
    );
    m.ellipsoid(
        V3::new(0.86, 0.0, 0.04),
        V3::new(0.14, 0.16, 0.12),
        6,
        4,
        Material::Core,
    );
    m
}

fn build_pu_drone() -> Mesh {
    let mut m = Mesh::default();
    m.ellipsoid(
        V3::new(0.0, 0.0, 0.08),
        V3::new(0.36, 0.36, 0.22),
        10,
        5,
        Material::Shell,
    );
    extruded_plate(
        &mut m,
        &[(0.15, 0.68), (-0.28, 0.46), (-0.28, -0.46), (0.15, -0.68)],
        -0.05,
        0.05,
        Material::Accent,
        Material::ShellLight,
    );
    m.ellipsoid(
        V3::new(0.0, 0.0, 0.30),
        V3::new(0.16, 0.16, 0.12),
        8,
        4,
        Material::Core,
    );
    tapered_rod(
        &mut m,
        V3::new(0.20, 0.0, -0.10),
        V3::new(0.68, 0.0, -0.10),
        0.07,
        0.05,
        6,
        Material::Dark,
    );
    m
}

fn build_pu_magnet() -> Mesh {
    let mut m = Mesh::default();
    for s in [-1.0_f32, 1.0] {
        append_box(
            &mut m,
            V3::new(s * 0.36, 0.0, 0.15),
            0.14,
            0.16,
            0.36,
            Material::Shell,
        );
        append_box(
            &mut m,
            V3::new(s * 0.36, 0.0, 0.56),
            0.15,
            0.17,
            0.12,
            Material::Core,
        );
    }
    append_box(
        &mut m,
        V3::new(0.0, 0.0, -0.30),
        0.50,
        0.16,
        0.14,
        Material::ShellLight,
    );
    m.torus_oriented(
        V3::new(0.0, 0.0, 0.55),
        0.52,
        0.04,
        14,
        4,
        V3::new(0.45, 0.2, 0.87),
        0.0,
        Material::Glow,
    );
    m
}

fn build_pu_ricochet() -> Mesh {
    let mut m = Mesh::default();
    crystal_xz(
        &mut m,
        V3::ZERO,
        0.44,
        0.64,
        0.44,
        1.0,
        0.0,
        Material::ShellLight,
        Material::Shell,
    );
    tapered_rod(
        &mut m,
        V3::new(-0.75, -0.32, 0.0),
        V3::new(0.0, 0.48, 0.10),
        0.055,
        0.055,
        6,
        Material::Core,
    );
    tapered_rod(
        &mut m,
        V3::new(0.0, 0.48, 0.10),
        V3::new(0.75, -0.22, -0.10),
        0.055,
        0.055,
        6,
        Material::Glow,
    );
    m
}

fn build_pu_homing() -> Mesh {
    let mut m = Mesh::default();
    tapered_rod(
        &mut m,
        V3::new(0.0, 0.0, -0.55),
        V3::new(0.0, 0.0, 0.45),
        0.19,
        0.17,
        8,
        Material::Shell,
    );
    tapered_rod(
        &mut m,
        V3::new(0.0, 0.0, 0.45),
        V3::new(0.0, 0.0, 0.82),
        0.17,
        0.01,
        8,
        Material::Core,
    );
    append_box(
        &mut m,
        V3::new(0.0, 0.0, -0.40),
        0.44,
        0.05,
        0.16,
        Material::Accent,
    );
    append_box(
        &mut m,
        V3::new(0.0, 0.0, -0.40),
        0.05,
        0.44,
        0.16,
        Material::Accent,
    );
    m.torus(
        V3::new(0.0, 0.0, 0.10),
        0.68,
        0.045,
        16,
        4,
        2,
        Material::Glow,
    );
    m
}

fn build_pu_chain() -> Mesh {
    let mut m = Mesh::default();
    tapered_rod(
        &mut m,
        V3::new(0.0, 0.0, -0.62),
        V3::new(0.0, 0.0, 0.42),
        0.14,
        0.10,
        8,
        Material::Dark,
    );
    m.torus(
        V3::new(0.0, 0.0, -0.15),
        0.34,
        0.055,
        12,
        4,
        2,
        Material::Accent,
    );
    m.torus(
        V3::new(0.0, 0.0, 0.22),
        0.46,
        0.055,
        12,
        4,
        2,
        Material::Shell,
    );
    m.ellipsoid(
        V3::new(0.0, 0.0, 0.56),
        V3::new(0.20, 0.20, 0.20),
        8,
        5,
        Material::Core,
    );
    tapered_rod(
        &mut m,
        V3::new(0.45, 0.2, 0.55),
        V3::new(0.0, 0.0, 0.56),
        0.045,
        0.045,
        5,
        Material::Glow,
    );
    tapered_rod(
        &mut m,
        V3::new(-0.45, -0.2, 0.45),
        V3::new(0.0, 0.0, 0.56),
        0.045,
        0.045,
        5,
        Material::Glow,
    );
    m
}

fn build_pu_repulsor() -> Mesh {
    let mut m = Mesh::default();
    m.ellipsoid(V3::ZERO, V3::new(0.32, 0.32, 0.32), 8, 5, Material::Core);
    m.torus_oriented(
        V3::ZERO,
        0.58,
        0.055,
        16,
        5,
        V3::new(0.35, 0.20, 0.91),
        0.0,
        Material::Shell,
    );
    m.torus_oriented(
        V3::ZERO,
        0.86,
        0.045,
        18,
        5,
        V3::new(-0.35, -0.20, 0.91),
        0.0,
        Material::Glow,
    );
    m
}

fn build_pu_laser() -> Mesh {
    let mut m = Mesh::default();
    tapered_rod(
        &mut m,
        V3::new(-0.68, 0.0, 0.0),
        V3::new(0.22, 0.0, 0.0),
        0.26,
        0.22,
        8,
        Material::Dark,
    );
    append_box(
        &mut m,
        V3::new(-0.20, 0.0, 0.0),
        0.34,
        0.44,
        0.10,
        Material::Shell,
    );
    append_box(
        &mut m,
        V3::new(-0.20, 0.0, 0.0),
        0.34,
        0.10,
        0.44,
        Material::Shell,
    );
    tapered_rod(
        &mut m,
        V3::new(0.15, 0.0, 0.0),
        V3::new(0.92, 0.0, 0.0),
        0.11,
        0.09,
        8,
        Material::Core,
    );
    m.torus(
        V3::new(0.24, 0.0, 0.0),
        0.28,
        0.05,
        12,
        4,
        0,
        Material::Glow,
    );
    m
}

fn build_pu_vortex() -> Mesh {
    let mut m = Mesh::default();
    m.ellipsoid(V3::ZERO, V3::new(0.28, 0.28, 0.28), 10, 6, Material::Dark);
    m.torus_oriented(
        V3::ZERO,
        0.54,
        0.08,
        18,
        6,
        V3::new(0.22, 0.18, 0.96),
        0.0,
        Material::Core,
    );
    m.torus_oriented(
        V3::ZERO,
        0.84,
        0.05,
        20,
        5,
        V3::new(-0.25, 0.32, 0.91),
        0.0,
        Material::Shell,
    );
    m
}

fn build_pu_time_slow() -> Mesh {
    let mut m = Mesh::default();
    tapered_rod(
        &mut m,
        V3::new(0.0, 0.0, 0.02),
        V3::new(0.0, 0.0, 0.62),
        0.06,
        0.48,
        8,
        Material::Shell,
    );
    tapered_rod(
        &mut m,
        V3::new(0.0, 0.0, -0.02),
        V3::new(0.0, 0.0, -0.62),
        0.06,
        0.48,
        8,
        Material::Shell,
    );
    append_box(
        &mut m,
        V3::new(0.0, 0.0, 0.65),
        0.52,
        0.52,
        0.06,
        Material::Accent,
    );
    append_box(
        &mut m,
        V3::new(0.0, 0.0, -0.65),
        0.52,
        0.52,
        0.06,
        Material::Accent,
    );
    m.torus_oriented(
        V3::ZERO,
        0.66,
        0.045,
        16,
        4,
        V3::new(0.38, 0.20, 0.90),
        0.0,
        Material::Core,
    );
    m
}

fn build_pu_ultra() -> Mesh {
    let mut m = Mesh::default();
    m.ellipsoid(V3::ZERO, V3::new(0.28, 0.28, 0.28), 8, 5, Material::Core);
    for dir in [
        V3::new(1.0, 0.0, 0.0),
        V3::new(-1.0, 0.0, 0.0),
        V3::new(0.0, 1.0, 0.0),
        V3::new(0.0, -1.0, 0.0),
        V3::new(0.0, 0.0, 1.0),
        V3::new(0.0, 0.0, -1.0),
    ] {
        tapered_rod(
            &mut m,
            dir * 0.22,
            dir * 0.86,
            0.16,
            0.01,
            4,
            Material::Accent,
        );
    }
    m.torus_oriented(
        V3::ZERO,
        0.72,
        0.04,
        16,
        4,
        V3::new(0.45, -0.45, 0.77),
        0.0,
        Material::Glow,
    );
    m
}

fn build_wpn_basic() -> Mesh {
    let mut m = Mesh::default();
    append_box(
        &mut m,
        V3::new(-0.22, 0.0, 0.0),
        0.38,
        0.24,
        0.22,
        Material::Shell,
    );
    tapered_rod(
        &mut m,
        V3::new(0.10, 0.0, 0.02),
        V3::new(0.85, 0.0, 0.02),
        0.11,
        0.09,
        8,
        Material::ShellLight,
    );
    m.ellipsoid(
        V3::new(0.92, 0.0, 0.02),
        V3::new(0.12, 0.12, 0.12),
        6,
        4,
        Material::Core,
    );
    m
}

fn build_wpn_heavy() -> Mesh {
    let mut m = Mesh::default();
    append_box(
        &mut m,
        V3::new(-0.25, 0.0, 0.0),
        0.48,
        0.34,
        0.28,
        Material::Dark,
    );
    tapered_rod(
        &mut m,
        V3::new(0.05, 0.0, 0.0),
        V3::new(0.70, 0.0, 0.0),
        0.20,
        0.18,
        8,
        Material::Shell,
    );
    tapered_rod(
        &mut m,
        V3::new(0.65, 0.0, 0.0),
        V3::new(0.98, 0.0, 0.0),
        0.18,
        0.02,
        8,
        Material::Core,
    );
    append_box(
        &mut m,
        V3::new(-0.35, 0.0, 0.0),
        0.22,
        0.56,
        0.06,
        Material::Accent,
    );
    m
}

fn build_wpn_rapid() -> Mesh {
    let mut m = Mesh::default();
    tapered_rod(
        &mut m,
        V3::new(-0.60, 0.0, 0.0),
        V3::new(-0.15, 0.0, 0.0),
        0.34,
        0.34,
        10,
        Material::Dark,
    );
    for i in 0..4 {
        let a = FRAC_PI_4 + FRAC_PI_2 * i as f32;
        let (oy, oz) = (a.cos() * 0.17, a.sin() * 0.17);
        tapered_rod(
            &mut m,
            V3::new(-0.15, oy, oz),
            V3::new(0.82, oy, oz),
            0.065,
            0.06,
            6,
            Material::Shell,
        );
    }
    m.torus(
        V3::new(0.45, 0.0, 0.0),
        0.25,
        0.045,
        12,
        4,
        0,
        Material::Core,
    );
    m
}

fn build_wpn_railgun() -> Mesh {
    let mut m = Mesh::default();
    append_box(
        &mut m,
        V3::new(-0.42, 0.0, 0.0),
        0.32,
        0.30,
        0.26,
        Material::Dark,
    );
    append_box(
        &mut m,
        V3::new(0.28, 0.20, 0.0),
        0.58,
        0.07,
        0.12,
        Material::Shell,
    );
    append_box(
        &mut m,
        V3::new(0.28, -0.20, 0.0),
        0.58,
        0.07,
        0.12,
        Material::Shell,
    );
    tapered_rod(
        &mut m,
        V3::new(-0.15, 0.0, 0.0),
        V3::new(0.95, 0.0, 0.0),
        0.07,
        0.05,
        6,
        Material::Core,
    );
    m
}

fn build_wpn_spread() -> Mesh {
    let mut m = Mesh::default();
    append_box(
        &mut m,
        V3::new(-0.32, 0.0, 0.0),
        0.34,
        0.28,
        0.22,
        Material::Dark,
    );
    for a in [-0.34_f32, 0.0, 0.34] {
        let end = V3::new(a.cos() * 0.82, a.sin() * 0.82, 0.0);
        tapered_rod(&mut m, V3::ZERO, end, 0.09, 0.07, 6, Material::Shell);
        m.ellipsoid(end * 1.08, V3::new(0.10, 0.10, 0.10), 6, 4, Material::Core);
    }
    m
}

fn build_wpn_plasma() -> Mesh {
    let mut m = Mesh::default();
    append_box(
        &mut m,
        V3::new(-0.38, 0.0, 0.0),
        0.34,
        0.30,
        0.24,
        Material::Dark,
    );
    append_box(
        &mut m,
        V3::new(0.18, 0.28, 0.0),
        0.42,
        0.07,
        0.10,
        Material::Shell,
    );
    append_box(
        &mut m,
        V3::new(0.18, -0.28, 0.0),
        0.42,
        0.07,
        0.10,
        Material::Shell,
    );
    m.ellipsoid(
        V3::new(0.32, 0.0, 0.0),
        V3::new(0.22, 0.22, 0.22),
        8,
        5,
        Material::Core,
    );
    m.ellipsoid(
        V3::new(0.74, 0.16, 0.08),
        V3::new(0.12, 0.12, 0.12),
        6,
        4,
        Material::Glow,
    );
    m.ellipsoid(
        V3::new(0.74, -0.16, -0.08),
        V3::new(0.12, 0.12, 0.12),
        6,
        4,
        Material::Glow,
    );
    m
}

fn build_wpn_flak() -> Mesh {
    let mut m = Mesh::default();
    tapered_rod(
        &mut m,
        V3::new(0.0, -0.45, -0.12),
        V3::new(0.0, 0.45, -0.12),
        0.28,
        0.28,
        8,
        Material::Dark,
    );
    for (oy, oz) in [
        (-0.14_f32, 0.14_f32),
        (0.14, 0.14),
        (-0.14, -0.04),
        (0.14, -0.04),
    ] {
        tapered_rod(
            &mut m,
            V3::new(-0.25, oy, oz),
            V3::new(0.68, oy, oz),
            0.09,
            0.12,
            6,
            Material::Shell,
        );
    }
    m.torus(
        V3::new(0.66, 0.0, 0.05),
        0.26,
        0.05,
        10,
        4,
        0,
        Material::Core,
    );
    m
}

fn build_wpn_mortar() -> Mesh {
    let mut m = Mesh::default();
    extruded_plate(
        &mut m,
        &poly_circle(6, 0.56, 0.0),
        -0.45,
        -0.25,
        Material::Shell,
        Material::Dark,
    );
    tapered_rod(
        &mut m,
        V3::new(-0.15, 0.0, -0.25),
        V3::new(0.38, 0.0, 0.58),
        0.28,
        0.34,
        10,
        Material::Shell,
    );
    m.ellipsoid(
        V3::new(0.45, 0.0, 0.68),
        V3::new(0.20, 0.20, 0.20),
        8,
        5,
        Material::Core,
    );
    m
}

fn build_relic_graviton() -> Mesh {
    let mut m = Mesh::default();
    crystal_xz(
        &mut m,
        V3::ZERO,
        0.28,
        0.42,
        0.28,
        1.0,
        0.0,
        Material::Core,
        Material::Glow,
    );
    m.torus_oriented(
        V3::ZERO,
        0.62,
        0.055,
        16,
        4,
        V3::new(0.45, 0.30, 0.84),
        0.0,
        Material::Shell,
    );
    m.torus_oriented(
        V3::ZERO,
        0.86,
        0.045,
        18,
        4,
        V3::new(-0.55, 0.40, 0.73),
        0.0,
        Material::Accent,
    );
    m
}

fn build_relic_soul_rivet() -> Mesh {
    let mut m = Mesh::default();
    let heart = [
        (0.0, 0.28),
        (0.36, 0.64),
        (0.72, 0.34),
        (0.62, -0.12),
        (0.0, -0.74),
        (-0.62, -0.12),
        (-0.72, 0.34),
        (-0.36, 0.64),
    ];
    extruded_xz_plate(
        &mut m,
        &heart,
        -0.15,
        0.15,
        Material::ShellLight,
        Material::Shell,
        Material::Dark,
    );
    for (rx, rz) in [(-0.36_f32, 0.26_f32), (0.36, 0.26), (0.0, -0.32)] {
        tapered_rod(
            &mut m,
            V3::new(rx, -0.24, rz),
            V3::new(rx, 0.24, rz),
            0.08,
            0.08,
            6,
            Material::Bone,
        );
    }
    m.ellipsoid(
        V3::new(0.0, 0.0, 0.04),
        V3::new(0.18, 0.22, 0.18),
        6,
        4,
        Material::Core,
    );
    m
}

fn build_relic_phase_shard() -> Mesh {
    let mut m = Mesh::default();
    crystal_xz(
        &mut m,
        V3::new(0.0, 0.0, 0.28),
        0.34,
        0.56,
        0.34,
        1.0,
        0.0,
        Material::ShellLight,
        Material::Shell,
    );
    crystal_xz(
        &mut m,
        V3::new(0.0, 0.0, -0.34),
        0.28,
        0.44,
        0.28,
        1.0,
        0.0,
        Material::Accent,
        Material::Glow,
    );
    m.torus_oriented(
        V3::ZERO,
        0.68,
        0.04,
        16,
        4,
        V3::new(0.20, 0.58, 0.79),
        0.0,
        Material::Core,
    );
    m
}

fn build_relic_aegis_relay() -> Mesh {
    let mut m = Mesh::default();
    extruded_plate(
        &mut m,
        &poly_circle(6, 0.54, 0.0),
        -0.10,
        0.10,
        Material::Shell,
        Material::Dark,
    );
    tapered_rod(
        &mut m,
        V3::new(0.0, 0.0, 0.08),
        V3::new(0.0, 0.0, 0.52),
        0.06,
        0.03,
        6,
        Material::Accent,
    );
    m.ellipsoid(
        V3::new(0.0, 0.0, 0.56),
        V3::new(0.14, 0.14, 0.14),
        6,
        4,
        Material::Core,
    );
    append_box(
        &mut m,
        V3::new(0.74, 0.0, 0.10),
        0.08,
        0.34,
        0.34,
        Material::ShellLight,
    );
    m.torus(
        V3::new(0.0, 0.0, 0.10),
        0.74,
        0.035,
        16,
        4,
        2,
        Material::Glow,
    );
    m
}

fn build_perm(kind: IconId) -> Mesh {
    let mut m = Mesh::default();
    append_oct_medallion(&mut m);
    match kind {
        IconId::PermDamage => {
            crystal_xz(
                &mut m,
                V3::new(0.0, 0.0, 0.22),
                0.24,
                0.44,
                0.24,
                1.0,
                0.0,
                Material::Core,
                Material::Shell,
            );
        }
        IconId::PermSpeed | IconId::PermDash => {
            extruded_plate(
                &mut m,
                &[(0.55, 0.0), (-0.18, 0.40), (0.02, 0.0), (-0.18, -0.40)],
                0.08,
                0.24,
                Material::Core,
                Material::Shell,
            );
        }
        IconId::PermDoubleDash => {
            extruded_plate(
                &mut m,
                &[(0.58, 0.0), (0.02, 0.36), (0.15, 0.0), (0.02, -0.36)],
                0.08,
                0.24,
                Material::Core,
                Material::Shell,
            );
            extruded_plate(
                &mut m,
                &[(0.05, 0.0), (-0.50, 0.36), (-0.35, 0.0), (-0.50, -0.36)],
                0.08,
                0.24,
                Material::Shell,
                Material::ShellLight,
            );
        }
        IconId::PermHp => {
            append_box(
                &mut m,
                V3::new(0.0, 0.0, 0.18),
                0.15,
                0.44,
                0.10,
                Material::Core,
            );
            append_box(
                &mut m,
                V3::new(0.0, 0.0, 0.18),
                0.44,
                0.15,
                0.10,
                Material::Core,
            );
        }
        IconId::PermFire => {
            for ox in [-0.22_f32, 0.0, 0.22] {
                tapered_rod(
                    &mut m,
                    V3::new(ox, 0.0, 0.08),
                    V3::new(ox, 0.0, 0.52),
                    0.08,
                    0.06,
                    6,
                    Material::Core,
                );
            }
        }
        IconId::PermShield => {
            extruded_plate(
                &mut m,
                &poly_circle(6, 0.46, 0.0),
                0.08,
                0.24,
                Material::Core,
                Material::Shell,
            );
        }
        IconId::PermUltra => {
            m.ellipsoid(
                V3::new(0.0, 0.0, 0.22),
                V3::new(0.24, 0.24, 0.24),
                8,
                4,
                Material::Core,
            );
            m.torus_oriented(
                V3::new(0.0, 0.0, 0.22),
                0.46,
                0.045,
                12,
                4,
                V3::new(0.4, -0.3, 0.86),
                0.0,
                Material::Glow,
            );
        }
        IconId::PermBoostCap => {
            append_box(
                &mut m,
                V3::new(0.0, 0.0, 0.20),
                0.40,
                0.24,
                0.16,
                Material::Shell,
            );
            append_box(
                &mut m,
                V3::new(0.45, 0.0, 0.20),
                0.08,
                0.13,
                0.10,
                Material::Core,
            );
        }
        _ => {
            m.torus(
                V3::new(0.0, 0.0, 0.18),
                0.42,
                0.048,
                14,
                4,
                2,
                Material::Shell,
            );
            crystal_xz(
                &mut m,
                V3::new(0.0, 0.0, 0.20),
                0.18,
                0.28,
                0.18,
                1.0,
                0.0,
                Material::Core,
                Material::Glow,
            );
        }
    }
    m
}

fn build_mutator(id: IconId) -> Mesh {
    let mut m = Mesh::default();
    match id {
        IconId::MutGlassCannon => {
            crystal_xz(
                &mut m,
                V3::ZERO,
                0.44,
                0.78,
                0.44,
                1.0,
                0.0,
                Material::ShellLight,
                Material::Shell,
            );
            m.torus_oriented(
                V3::ZERO,
                0.78,
                0.045,
                14,
                4,
                V3::new(0.55, -0.30, 0.78),
                0.0,
                Material::Core,
            );
        }
        IconId::MutBulletHell => {
            m.ellipsoid(V3::ZERO, V3::new(0.26, 0.26, 0.26), 8, 4, Material::Core);
            for i in 0..6 {
                let a = TAU * i as f32 / 6.0;
                m.ellipsoid(
                    V3::new(a.cos() * 0.68, a.sin() * 0.68, (a * 2.0).sin() * 0.18),
                    V3::new(0.14, 0.14, 0.14),
                    6,
                    4,
                    Material::Shell,
                );
            }
        }
        IconId::MutDrift => {
            extruded_plate(
                &mut m,
                &[(0.76, 0.0), (0.0, 0.68), (-0.76, 0.0), (0.0, -0.68)],
                -0.10,
                0.10,
                Material::ShellLight,
                Material::Shell,
            );
            m.torus_oriented(
                V3::ZERO,
                0.76,
                0.045,
                14,
                4,
                V3::new(0.35, 0.48, 0.80),
                0.0,
                Material::Core,
            );
        }
        IconId::MutFrenzy => {
            for i in 0..4 {
                let a = TAU * i as f32 / 4.0;
                tapered_rod(
                    &mut m,
                    V3::new(a.cos() * 0.1, a.sin() * 0.1, -0.3),
                    V3::new((a + 0.4).cos() * 0.82, (a + 0.4).sin() * 0.82, 0.45),
                    0.14,
                    0.02,
                    4,
                    Material::Shell,
                );
            }
            m.ellipsoid(
                V3::new(0.0, 0.0, 0.06),
                V3::new(0.24, 0.24, 0.24),
                6,
                4,
                Material::Core,
            );
        }
        _ => {
            append_box(&mut m, V3::ZERO, 0.48, 0.48, 0.48, Material::Shell);
            append_box(&mut m, V3::ZERO, 0.54, 0.18, 0.54, Material::Dark);
            append_box(&mut m, V3::ZERO, 0.18, 0.54, 0.54, Material::Dark);
            m.ellipsoid(
                V3::new(0.0, 0.0, 0.52),
                V3::new(0.16, 0.16, 0.08),
                6,
                4,
                Material::Core,
            );
        }
    }
    m
}

fn build_arena(id: IconId) -> Mesh {
    let mut m = Mesh::default();
    match id {
        IconId::ArenaCircle => {
            extruded_plate(
                &mut m,
                &poly_circle(16, 0.88, 0.0),
                -0.16,
                0.08,
                Material::Shell,
                Material::Dark,
            );
            m.torus(
                V3::new(0.0, 0.0, 0.10),
                0.84,
                0.045,
                18,
                4,
                2,
                Material::Core,
            );
        }
        IconId::ArenaDonut => {
            m.torus(V3::ZERO, 0.66, 0.24, 16, 6, 2, Material::Shell);
            m.torus(
                V3::new(0.0, 0.0, 0.22),
                0.82,
                0.04,
                16,
                4,
                2,
                Material::Core,
            );
        }
        IconId::ArenaCross => {
            let (s, l) = (0.34_f32, 0.88_f32);
            let pts = [
                (-s, l),
                (s, l),
                (s, s),
                (l, s),
                (l, -s),
                (s, -s),
                (s, -l),
                (-s, -l),
                (-s, -s),
                (-l, -s),
                (-l, s),
                (-s, s),
            ];
            extruded_plate(&mut m, &pts, -0.16, 0.10, Material::Shell, Material::Dark);
            m.ellipsoid(
                V3::new(0.0, 0.0, 0.14),
                V3::new(0.20, 0.20, 0.08),
                8,
                4,
                Material::Core,
            );
        }
        _ => {
            extruded_plate(
                &mut m,
                &[(0.0, 0.92), (0.92, 0.0), (0.0, -0.92), (-0.92, 0.0)],
                -0.16,
                0.10,
                Material::Shell,
                Material::Dark,
            );
            append_box(
                &mut m,
                V3::new(0.0, 0.0, 0.13),
                0.36,
                0.36,
                0.04,
                Material::Core,
            );
        }
    }
    m
}

fn build_event(id: IconId) -> Mesh {
    let mut m = Mesh::default();
    match id {
        IconId::EvMeteor => {
            crystal_xz(
                &mut m,
                V3::new(0.18, -0.12, 0.14),
                0.42,
                0.42,
                0.38,
                1.0,
                0.0,
                Material::ShellLight,
                Material::Shell,
            );
            tapered_rod(
                &mut m,
                V3::new(0.1, -0.1, 0.1),
                V3::new(-0.72, 0.62, 0.68),
                0.26,
                0.03,
                6,
                Material::Core,
            );
        }
        IconId::EvSolarFlare => {
            m.ellipsoid(V3::ZERO, V3::new(0.38, 0.38, 0.38), 10, 5, Material::Core);
            for i in 0..6 {
                let a = TAU * i as f32 / 6.0;
                tapered_rod(
                    &mut m,
                    V3::new(a.cos() * 0.3, a.sin() * 0.3, 0.0),
                    V3::new(
                        a.cos() * 0.90,
                        a.sin() * 0.90,
                        if i % 2 == 0 { 0.2 } else { -0.2 },
                    ),
                    0.14,
                    0.01,
                    4,
                    Material::Shell,
                );
            }
        }
        _ => {
            m.ellipsoid(
                V3::new(-0.22, 0.16, 0.10),
                V3::new(0.42, 0.36, 0.32),
                8,
                5,
                Material::Shell,
            );
            m.ellipsoid(
                V3::new(0.28, -0.16, -0.08),
                V3::new(0.38, 0.34, 0.28),
                8,
                5,
                Material::Accent,
            );
            m.torus_oriented(
                V3::ZERO,
                0.68,
                0.045,
                16,
                4,
                V3::new(0.3, 0.3, 0.9),
                0.0,
                Material::Core,
            );
        }
    }
    m
}

fn build_medal_or_trophy(id: IconId) -> Mesh {
    let mut m = Mesh::default();
    match id {
        IconId::AchCatCombat => {
            extruded_xz_plate(
                &mut m,
                &poly_circle(6, 0.72, 0.0),
                -0.08,
                0.08,
                Material::Dark,
                Material::Dark,
                Material::Shell,
            );
            append_box(
                &mut m,
                V3::new(0.0, 0.12, 0.0),
                0.12,
                0.10,
                0.56,
                Material::ShellLight,
            );
            append_box(
                &mut m,
                V3::new(0.0, 0.12, -0.18),
                0.44,
                0.10,
                0.09,
                Material::Core,
            );
        }
        IconId::AchCatSurvival => {
            let pts = [
                (0.0, 0.74),
                (0.58, 0.42),
                (0.48, -0.20),
                (0.0, -0.74),
                (-0.48, -0.20),
                (-0.58, 0.42),
            ];
            extruded_xz_plate(
                &mut m,
                &pts,
                -0.10,
                0.10,
                Material::Shell,
                Material::Dark,
                Material::Dark,
            );
            crystal_xz(
                &mut m,
                V3::new(0.0, 0.14, 0.04),
                0.22,
                0.36,
                0.10,
                1.0,
                0.0,
                Material::Core,
                Material::Glow,
            );
        }
        IconId::AchCatBosses => {
            let pts = [
                (-0.56, -0.32),
                (0.56, -0.32),
                (0.68, 0.46),
                (0.26, 0.06),
                (0.0, 0.62),
                (-0.26, 0.06),
                (-0.68, 0.46),
            ];
            extruded_xz_plate(
                &mut m,
                &pts,
                -0.12,
                0.12,
                Material::ShellLight,
                Material::Shell,
                Material::Dark,
            );
            m.ellipsoid(
                V3::new(0.0, 0.14, 0.10),
                V3::new(0.15, 0.10, 0.15),
                6,
                4,
                Material::Core,
            );
        }
        IconId::AchCatMastery => {
            crystal_xz(
                &mut m,
                V3::ZERO,
                0.48,
                0.72,
                0.48,
                1.0,
                0.0,
                Material::ShellLight,
                Material::Shell,
            );
            m.torus(V3::ZERO, 0.72, 0.05, 14, 4, 2, Material::Core);
        }
        IconId::AchCatCareer => {
            extruded_xz_plate(
                &mut m,
                &poly_circle(8, 0.72, FRAC_PI_8),
                -0.10,
                0.10,
                Material::Dark,
                Material::Shell,
                Material::Shell,
            );
            m.ellipsoid(
                V3::new(0.0, 0.12, 0.0),
                V3::new(0.26, 0.12, 0.26),
                8,
                4,
                Material::Core,
            );
        }
        IconId::AchSecretLocked => {
            crystal_xz(
                &mut m,
                V3::ZERO,
                0.38,
                0.68,
                0.38,
                1.0,
                0.0,
                Material::Dark,
                Material::Shell,
            );
            m.torus_oriented(
                V3::ZERO,
                0.68,
                0.045,
                14,
                4,
                V3::new(0.55, -0.25, 0.80),
                0.0,
                Material::Accent,
            );
        }
        _ => {
            // ToastUnlock chalice trophy
            tapered_rod(
                &mut m,
                V3::new(0.0, 0.0, -0.62),
                V3::new(0.0, 0.0, -0.46),
                0.40,
                0.30,
                8,
                Material::Dark,
            );
            tapered_rod(
                &mut m,
                V3::new(0.0, 0.0, -0.46),
                V3::new(0.0, 0.0, -0.12),
                0.11,
                0.11,
                6,
                Material::Accent,
            );
            tapered_rod(
                &mut m,
                V3::new(0.0, 0.0, -0.12),
                V3::new(0.0, 0.0, 0.52),
                0.18,
                0.54,
                10,
                Material::Shell,
            );
            m.torus(
                V3::new(0.0, 0.0, 0.26),
                0.54,
                0.055,
                14,
                4,
                2,
                Material::Core,
            );
        }
    }
    m
}

fn build_mesh_for_icon(id: IconId) -> Mesh {
    match id {
        IconId::TitleCrest => build_title_crest(),
        IconId::PuHeal => build_pu_heal(),
        IconId::PuShield => build_pu_shield(),
        IconId::PuDamage | IconId::TempOverdrive => build_pu_damage(),
        IconId::PuSpeed | IconId::TempHaste => build_pu_speed(),
        IconId::PuFirerate | IconId::TempRapidfire => build_pu_firerate(),
        IconId::PuBoost => build_pu_boost(),
        IconId::PuWeapon => build_pu_weapon(),
        IconId::PuDrone => build_pu_drone(),
        IconId::PuMagnet | IconId::TempMagnet => build_pu_magnet(),
        IconId::PuRicochet => build_pu_ricochet(),
        IconId::PuHoming => build_pu_homing(),
        IconId::PuChain => build_pu_chain(),
        IconId::PuRepulsor => build_pu_repulsor(),
        IconId::PuLaser => build_pu_laser(),
        IconId::PuVortex => build_pu_vortex(),
        IconId::PuTimeSlow => build_pu_time_slow(),
        IconId::PuUltra | IconId::TempUltraFlux => build_pu_ultra(),
        IconId::WpnBasic => build_wpn_basic(),
        IconId::WpnHeavy => build_wpn_heavy(),
        IconId::WpnRapid => build_wpn_rapid(),
        IconId::WpnRailgun => build_wpn_railgun(),
        IconId::WpnSpread => build_wpn_spread(),
        IconId::WpnPlasma => build_wpn_plasma(),
        IconId::WpnFlak => build_wpn_flak(),
        IconId::WpnMortar => build_wpn_mortar(),
        IconId::RelicGraviton => build_relic_graviton(),
        IconId::RelicSoulRivet => build_relic_soul_rivet(),
        IconId::RelicPhaseShard => build_relic_phase_shard(),
        IconId::RelicAegisRelay => build_relic_aegis_relay(),
        IconId::TempGuard => build_pu_shield(),
        IconId::TempBoostOverdrive => build_pu_boost(),
        IconId::TempCritLens => build_perm(IconId::PermCrit),
        IconId::PermDamage
        | IconId::PermSpeed
        | IconId::PermHp
        | IconId::PermFire
        | IconId::PermShield
        | IconId::PermUltra
        | IconId::PermDash
        | IconId::PermDoubleDash
        | IconId::PermBoostCap
        | IconId::PermCrit => build_perm(id),
        IconId::MutGlassCannon
        | IconId::MutBulletHell
        | IconId::MutDrift
        | IconId::MutFrenzy
        | IconId::MutIronMan => build_mutator(id),
        IconId::ArenaCircle | IconId::ArenaDonut | IconId::ArenaCross | IconId::ArenaDiamond => {
            build_arena(id)
        }
        IconId::EvMeteor | IconId::EvSolarFlare | IconId::EvNebula => build_event(id),
        _ => build_medal_or_trophy(id),
    }
}

fn cache_slot(id: IconId) -> usize {
    id as usize
}

static ICON_MESHES: OnceLock<Vec<Option<Mesh>>> = OnceLock::new();

fn icon_mesh(id: IconId) -> &'static Mesh {
    let table = ICON_MESHES.get_or_init(|| {
        let mut acc: Vec<Option<Mesh>> = std::iter::repeat_with(|| None).take(256).collect();
        for &icon_id in crate::render::icons::ALL_ICON_IDS {
            if icon_id.is_3d() {
                let idx = cache_slot(icon_id);
                if idx < acc.len() {
                    acc[idx] = Some(build_mesh_for_icon(icon_id));
                }
            }
        }
        acc
    });
    table[cache_slot(id)]
        .as_ref()
        .expect("3D icon mesh must exist for IconId::is_3d")
}

/// Draws any 3D spinning `Mesh` icon centered at `(cx, cy)`.
/// Automatically locks to a readable isometric hero angle at micro HUD sizes (`radius <= 9.5`)
/// or when `reduce_motion` is true.
#[allow(clippy::too_many_arguments)]
pub fn draw_3d_icon(
    id: IconId,
    cx: f32,
    cy: f32,
    radius: f32,
    color: [u8; 3],
    time: f32,
    reduce_motion: bool,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    draw_3d_icon_with_palette(
        id,
        cx,
        cy,
        radius,
        color,
        time,
        reduce_motion,
        None,
        alpha,
        add,
    );
}

/// Draws the Main Menu orbital Pod crest tinted by the player's equipped skin palette.
#[allow(clippy::too_many_arguments)]
pub fn draw_title_crest_3d(
    cx: f32,
    cy: f32,
    radius: f32,
    time: f32,
    reduce_motion: bool,
    palette: Palette,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    draw_3d_icon_with_palette(
        IconId::TitleCrest,
        cx,
        cy,
        radius,
        palette.accent,
        time,
        reduce_motion,
        Some(palette),
        alpha,
        add,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_3d_icon_with_palette(
    id: IconId,
    cx: f32,
    cy: f32,
    radius: f32,
    color: [u8; 3],
    time: f32,
    reduce_motion: bool,
    skin_palette: Option<Palette>,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    if radius <= 1.0 {
        return;
    }
    let mesh = icon_mesh(id);
    let ph = (id as usize as f32) * 0.65;
    let small_static = reduce_motion || radius <= 9.5;
    let (pitch, roll, yaw) = if matches!(
        id,
        IconId::ArenaCircle | IconId::ArenaDonut | IconId::ArenaCross | IconId::ArenaDiamond
    ) {
        (
            0.08,
            0.05,
            if small_static {
                0.35
            } else {
                time * 0.55 + ph * 0.2
            },
        )
    } else if small_static {
        (0.14, -0.10, 0.62)
    } else {
        let speed = if matches!(
            id,
            IconId::PuHeal
                | IconId::PuShield
                | IconId::PuDamage
                | IconId::PuSpeed
                | IconId::PuFirerate
                | IconId::PuBoost
                | IconId::PuWeapon
                | IconId::PuDrone
                | IconId::PuMagnet
                | IconId::PuRicochet
                | IconId::PuHoming
                | IconId::PuChain
                | IconId::PuRepulsor
                | IconId::PuLaser
                | IconId::PuVortex
                | IconId::PuTimeSlow
                | IconId::PuUltra
                | IconId::WpnBasic
                | IconId::WpnHeavy
                | IconId::WpnRapid
                | IconId::WpnRailgun
                | IconId::WpnSpread
                | IconId::WpnPlasma
                | IconId::WpnFlak
                | IconId::WpnMortar
                | IconId::RelicGraviton
                | IconId::RelicSoulRivet
                | IconId::RelicPhaseShard
                | IconId::RelicAegisRelay
        ) {
            1.45
        } else {
            1.05
        };
        (
            (time * 0.9 + ph).sin() * 0.16,
            (time * 0.7 + ph).cos() * 0.10,
            time * speed + ph,
        )
    };

    let colors = if let Some(p) = skin_palette {
        [
            p.body,
            mix_rgb(p.body, [255, 255, 255], 0.24),
            [16, 28, 46],
            p.accent,
            p.glow,
            p.eye,
            [255, 246, 204],
            p.cheek,
        ]
    } else {
        [
            color,
            mix_rgb(color, [255, 255, 255], 0.24),
            [16, 28, 46],
            mix_rgb(color, [255, 255, 255], 0.38),
            color,
            [240, 250, 255],
            [255, 246, 204],
            [224, 236, 248],
        ]
    };

    add.glow(
        cx,
        cy,
        radius * 1.18,
        1.8,
        linear_rgba_f(color, if reduce_motion { 0.18 } else { 0.28 }, 1.25),
    );
    draw_meshes_combined(
        &[mesh],
        alpha,
        [cx, cy],
        Vec2::new(1.0, 0.0),
        radius * 0.94,
        pitch,
        roll,
        yaw,
        &colors,
        1.0,
        true,
        true,
    );
}
