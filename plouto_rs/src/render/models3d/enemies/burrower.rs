//! Burrower: a low drill craft. A ridged boring cone in front, overlapping back plates and two
//! digging claws.
use super::super::geom::*;
use super::super::EnemyAnim;

pub(crate) fn build_mesh() -> Mesh {
    let mut mesh = Mesh::default();
    // Back plates, stepping down toward the tail.
    for (i, x) in [0.0_f32, -7.0, -13.0].iter().enumerate() {
        let k = 1.0 - i as f32 * 0.18;
        mesh.ellipsoid(
            V3::new(*x, 0.0, 2.0 - i as f32),
            V3::new(6.5 * k, 11.0 * k, 6.5 * k),
            12,
            8,
            if i == 1 { Material::ShellLight } else { Material::Shell },
        );
        tapered_rod(&mut mesh, V3::new(*x, 0.0, 7.0 * k), V3::new(x - 6.0, 0.0, 11.0 * k), 1.8 * k, 0.3, 6, Material::Accent);
    }
    mesh.ellipsoid(V3::new(-2.0, 0.0, -3.0), V3::new(13.0, 9.0, 3.0), 12, 6, Material::Dark);
    mesh
}

/// The drill turns (fast while digging) and the claws scrape.
pub(crate) fn animated_parts(a: &EnemyAnim<'_>) -> Mesh {
    let mut mesh = Mesh::default();
    let clock = if a.reduce_motion { 0.0 } else { a.time + a.seed };
    let digging = a.windup.clamp(0.0, 1.0);
    let spin = clock * (3.0 + digging * 22.0);
    // Drill: stepped collars to a point, with a spiral of teeth.
    for (x, r, m) in [(6.0, 8.0, Material::Dark), (10.0, 6.0, Material::ShellLight), (14.0, 4.0, Material::Dark)] {
        tapered_rod(&mut mesh, V3::new(x, 0.0, 1.0), V3::new(x + 4.0, 0.0, 1.0), r, r * 0.72, 10, m);
    }
    tapered_rod(&mut mesh, V3::new(18.0, 0.0, 1.0), V3::new(25.0, 0.0, 1.0), 2.6, 0.2, 8, Material::Accent);
    for i in 0..6 {
        let t = i as f32 / 6.0;
        let ang = spin + i as f32 * 1.9;
        let r = 8.0 - t * 5.0;
        let at = V3::new(8.0 + t * 12.0, ang.cos() * r, 1.0 + ang.sin() * r);
        mesh.ellipsoid(at, V3::new(1.6, 1.6, 1.6), 6, 4, Material::Glow);
    }
    for side in [-1.0_f32, 1.0] {
        let scrape = (clock * 9.0 + side * 1.5).sin() * 2.0 * (0.4 + digging);
        let elbow = V3::new(3.0, side * 14.0, 0.0);
        let tip = V3::new(14.0 + scrape, side * 12.0, -3.0);
        tapered_rod(&mut mesh, V3::new(-2.0, side * 9.0, 0.0), elbow, 2.8, 2.4, 7, Material::Shell);
        tapered_rod(&mut mesh, elbow, tip, 2.6, 0.4, 7, Material::Accent);
        mesh.ellipsoid(V3::new(3.0, side * 6.0, 6.0), V3::new(1.5, 1.5, 1.4), 8, 5, Material::Eye);
    }
    mesh
}
