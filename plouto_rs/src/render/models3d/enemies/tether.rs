//! Tether Twin: a slim interceptor whose two long prongs hold the beam emitter between them.
use super::super::geom::*;
use super::super::EnemyAnim;

pub(crate) fn build_mesh() -> Mesh {
    let mut mesh = Mesh::default();
    extruded_plate(
        &mut mesh,
        &[(8.0, 0.0), (0.0, 6.5), (-13.0, 4.0), (-16.0, 0.0), (-13.0, -4.0), (0.0, -6.5)],
        -3.0,
        3.2,
        Material::Shell,
        Material::Dark,
    );
    for side in [-1.0_f32, 1.0] {
        // Swept vane.
        extruded_plate(
            &mut mesh,
            &[(-2.0, side * 5.0), (-10.0, side * 17.0), (-15.0, side * 16.0), (-11.0, side * 4.0)],
            -1.0,
            1.4,
            Material::ShellLight,
            Material::Dark,
        );
        tapered_rod(&mut mesh, V3::new(-10.0, side * 16.0, 0.2), V3::new(-19.0, side * 16.5, 0.2), 1.6, 0.5, 6, Material::Accent);
    }
    mesh.ellipsoid(V3::new(-5.0, 0.0, 4.0), V3::new(5.5, 3.0, 2.8), 10, 6, Material::ShellLight);
    mesh
}

/// The prongs open for the beam; an enraged twin burns hot.
pub(crate) fn animated_parts(a: &EnemyAnim<'_>) -> Mesh {
    let mut mesh = Mesh::default();
    let clock = if a.reduce_motion { 0.0 } else { a.time + a.seed };
    let open = a.windup.clamp(0.0, 1.0).max(if a.is_active { 1.0 } else { 0.0 });
    let spread = 5.0 + open * 5.0;
    for side in [-1.0_f32, 1.0] {
        let elbow = V3::new(8.0, side * (spread + 3.0), 1.0);
        let tip = V3::new(19.0, side * spread, 1.5);
        tapered_rod(&mut mesh, V3::new(1.0, side * 4.0, 0.5), elbow, 2.6, 2.0, 7, Material::ShellLight);
        tapered_rod(&mut mesh, elbow, tip, 2.0, 0.8, 7, Material::Shell);
        mesh.ellipsoid(tip, V3::new(1.7, 1.7, 1.7), 8, 5, Material::Glow);
    }
    let r = 2.8 + open * 1.6 + (clock * 8.0).sin() * 0.3;
    mesh.ellipsoid(V3::new(12.0, 0.0, 2.0), V3::new(r, r, r), 10, 7, Material::Eye);
    mesh
}
