//! Harvester: a salvage craft. A round cargo basket under a small cockpit, with three grabbing
//! claws reaching forward.
use super::super::geom::*;
use super::super::EnemyAnim;

pub(crate) fn build_mesh() -> Mesh {
    let mut mesh = Mesh::default();
    // Basket rim and struts.
    mesh.torus(V3::new(-4.0, 0.0, -1.0), 11.0, 2.0, 18, 7, 2, Material::Shell);
    mesh.torus(V3::new(-4.0, 0.0, -6.0), 7.0, 1.2, 14, 6, 2, Material::Dark);
    for i in 0..6 {
        let a = i as f32 * std::f32::consts::TAU / 6.0;
        let (s, c) = a.sin_cos();
        tapered_rod(
            &mut mesh,
            V3::new(-4.0 + c * 11.0, s * 11.0, -1.0),
            V3::new(-4.0 + c * 7.0, s * 7.0, -6.0),
            0.9,
            0.9,
            5,
            Material::ShellLight,
        );
    }
    mesh.ellipsoid(V3::new(9.0, 0.0, 3.0), V3::new(6.0, 5.0, 4.0), 12, 7, Material::ShellLight);
    mesh.ellipsoid(V3::new(13.0, 0.0, 4.5), V3::new(2.4, 3.0, 2.0), 8, 5, Material::Eye);
    for side in [-1.0_f32, 1.0] {
        tapered_rod(&mut mesh, V3::new(-13.0, side * 7.0, 0.0), V3::new(-21.0, side * 8.5, 0.0), 3.0, 2.0, 9, Material::Dark);
        mesh.torus_x(V3::new(-21.0, side * 8.5, 0.0), 2.0, 0.6, Material::Accent);
    }
    mesh
}

/// Claws open and close; the basket fills with loot (`support_pulse` is the share carried).
pub(crate) fn animated_parts(a: &EnemyAnim<'_>) -> Mesh {
    let mut mesh = Mesh::default();
    let clock = if a.reduce_motion { 0.0 } else { a.time + a.seed };
    let grip = (clock * 4.0).sin() * 1.6;
    for (side, z) in [(-1.0_f32, 0.0_f32), (1.0, 0.0), (0.0, -6.0)] {
        let root = V3::new(7.0, side * 6.0, z * 0.6);
        let elbow = V3::new(17.0, side * (12.0 + grip), z - 1.0);
        let tip = V3::new(23.0, side * (5.0 + grip), z * 0.5 - 1.0);
        tapered_rod(&mut mesh, root, elbow, 2.0, 1.6, 6, Material::Shell);
        tapered_rod(&mut mesh, elbow, tip, 1.6, 0.4, 6, Material::Accent);
        mesh.ellipsoid(elbow, V3::new(2.0, 2.0, 2.0), 7, 5, Material::Dark);
    }
    let load = (a.support_pulse.clamp(0.0, 1.0) * 3.0).round() as usize;
    for i in 0..load {
        let at = [V3::new(-6.0, -4.0, 1.0), V3::new(-7.0, 4.0, 1.5), V3::new(-1.0, 0.0, 3.0)][i];
        let spin = clock * 2.0 + i as f32 * 2.0;
        mesh.ellipsoid(at, V3::new(3.6, 3.6, 3.6), 8, 6, Material::Core);
        mesh.torus_x(at + V3::new(0.0, 0.0, 0.0), 4.4 + spin.sin() * 0.4, 0.5, Material::Glow);
    }
    mesh
}
