//! Splitter: three armoured cells clamped round one core, so it reads as three things waiting to
//! come apart. A shard is one of those cells on its own.
use super::super::geom::*;
use super::super::EnemyAnim;
use std::f32::consts::TAU;

/// Directions of the three cells; the first points forward.
const CELLS: [f32; 3] = [0.0, TAU / 3.0, -TAU / 3.0];

fn cell(mesh: &mut Mesh, a: f32, reach: f32, size: f32) {
    let (s, c) = a.sin_cos();
    let at = V3::new(c * reach, s * reach, 0.0);
    mesh.ellipsoid(at, V3::new(9.0 * size, 9.0 * size, 6.5 * size), 12, 8, Material::Shell);
    mesh.ellipsoid(
        at + V3::new(c * 1.6 * size, s * 1.6 * size, 3.6 * size),
        V3::new(5.4 * size, 5.4 * size, 4.2 * size),
        10,
        6,
        Material::ShellLight,
    );
    // A blunt claw on the outer edge and a lit nucleus on top.
    tapered_rod(
        mesh,
        at + V3::new(c * 7.0 * size, s * 7.0 * size, 0.0),
        at + V3::new(c * 14.0 * size, s * 14.0 * size, -1.0),
        2.8 * size,
        0.6,
        6,
        Material::Accent,
    );
    mesh.ellipsoid(
        at + V3::new(c * 2.6 * size, s * 2.6 * size, 7.0 * size),
        V3::new(2.0 * size, 2.0 * size, 1.6 * size),
        8,
        5,
        Material::Core,
    );
}

pub(crate) fn build_mesh() -> Mesh {
    let mut mesh = Mesh::default();
    mesh.cylinder_z(V3::new(0.0, 0.0, 0.0), 6.0, -4.0, 4.0, 12, Material::Dark);
    mesh.torus(V3::new(0.0, 0.0, -4.5), 6.0, 1.0, 16, 6, 2, Material::Glow);
    mesh
}

/// The cells breathe apart, and strain wide while it winds up a slam.
pub(crate) fn animated_parts(a: &EnemyAnim<'_>) -> Mesh {
    let mut mesh = Mesh::default();
    let clock = if a.reduce_motion { 0.0 } else { a.time + a.seed };
    let strain = a.windup.clamp(0.0, 1.0);
    let reach = 10.0 + (clock * 3.4).sin() * 0.8 + strain * 4.0 - if a.is_active { 2.0 } else { 0.0 };
    for (i, &cell_a) in CELLS.iter().enumerate() {
        cell(&mut mesh, cell_a, reach, 1.0);
        // Membrane strands between the core and each cell.
        let (s, c) = (cell_a + TAU / 6.0).sin_cos();
        let knot = V3::new(c * 8.0, s * 8.0, 2.0 + (clock * 5.0 + i as f32).sin() * 0.6);
        for n in [cell_a, cell_a + TAU / 3.0] {
            tapered_rod(&mut mesh, knot, V3::new(n.cos() * reach, n.sin() * reach, 1.0), 1.0, 0.7, 5, Material::Glow);
        }
    }
    let r = 3.6 + strain * 2.0;
    mesh.ellipsoid(V3::new(0.0, 0.0, 6.0), V3::new(r, r, r), 10, 7, Material::Eye);
    mesh
}

pub(crate) fn build_shard_mesh() -> Mesh {
    let mut mesh = Mesh::default();
    cell(&mut mesh, 0.0, 0.0, 0.85);
    mesh
}

/// Two whipping tail fins.
pub(crate) fn shard_parts(a: &EnemyAnim<'_>) -> Mesh {
    let mut mesh = Mesh::default();
    let clock = if a.reduce_motion { 0.0 } else { a.time + a.seed };
    for side in [-1.0_f32, 1.0] {
        let sway = (clock * 11.0 + side).sin() * 2.2;
        tapered_rod(
            &mut mesh,
            V3::new(-5.0, side * 3.0, 0.0),
            V3::new(-16.0, side * 7.0 + sway, 0.0),
            2.2,
            0.4,
            6,
            Material::ShellLight,
        );
    }
    mesh.ellipsoid(V3::new(7.0, 0.0, 2.0), V3::new(1.8, 2.0, 1.8), 8, 5, Material::Eye);
    mesh
}
