//! Conductor: a tall command craft. A narrow spire carries a turning halo of tuning forks, and a
//! single baton arm points ahead.
use super::super::geom::*;
use super::super::EnemyAnim;
use std::f32::consts::TAU;

pub(crate) fn build_mesh() -> Mesh {
    let mut mesh = Mesh::default();
    extruded_plate(
        &mut mesh,
        &[(11.0, 0.0), (2.0, 8.0), (-8.0, 9.0), (-12.0, 0.0), (-8.0, -9.0), (2.0, -8.0)],
        -5.0,
        -0.5,
        Material::Shell,
        Material::Dark,
    );
    // Robe-like stepped spire.
    mesh.cylinder_z(V3::new(-2.0, 0.0, 0.0), 6.0, -0.5, 4.0, 12, Material::ShellLight);
    mesh.cylinder_z(V3::new(-2.0, 0.0, 0.0), 3.6, 4.0, 11.0, 10, Material::Shell);
    mesh.ellipsoid(V3::new(-2.0, 0.0, 13.5), V3::new(3.6, 3.6, 3.6), 12, 8, Material::Core);
    for side in [-1.0_f32, 1.0] {
        extruded_plate(
            &mut mesh,
            &[(-4.0, side * 8.0), (-9.0, side * 16.0), (-16.0, side * 12.0), (-10.0, side * 6.0)],
            -3.0,
            -1.0,
            Material::ShellLight,
            Material::Dark,
        );
    }
    mesh
}

/// The halo turns and rises, and the baton sweeps up before a note.
pub(crate) fn animated_parts(a: &EnemyAnim<'_>) -> Mesh {
    let mut mesh = Mesh::default();
    let clock = if a.reduce_motion { 0.0 } else { a.time + a.seed };
    let raise = a.windup.clamp(0.0, 1.0);
    let spin = clock * (0.9 + raise * 3.0);
    let lift = 11.0 + raise * 4.0;
    mesh.torus(V3::new(-2.0, 0.0, lift), 11.0, 0.8, 22, 6, 2, Material::Glow);
    for i in 0..4 {
        let (s, c) = (spin + i as f32 * TAU / 4.0).sin_cos();
        let at = V3::new(-2.0 + c * 11.0, s * 11.0, lift);
        tapered_rod(&mut mesh, at, at + V3::new(0.0, 0.0, 6.0), 1.4, 0.4, 6, Material::Accent);
    }
    let sway = (clock * 3.0).sin() * 3.0 * (1.0 - raise);
    let tip = V3::new(20.0 - raise * 5.0, 8.0 + sway, 3.0 + raise * 13.0);
    tapered_rod(&mut mesh, V3::new(3.0, 6.0, 2.0), tip, 1.3, 0.7, 6, Material::ShellLight);
    let r = 1.8 + raise * 2.2;
    mesh.ellipsoid(tip, V3::new(r, r, r), 9, 6, Material::Eye);
    mesh
}
