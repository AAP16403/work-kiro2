//! Sentinel role: a hovering plated escort craft. A narrow hull with a tall generator fin, and two
//! forward-swept arms that carry the shield projector well ahead of the nose.
use super::super::geom::*;
use super::super::EnemyAnim;

const SIDES: [f32; 2] = [-1.0, 1.0];
/// Projector arm tip when the shield is up; the arms droop and fold in when it is broken.
const TIP: V3 = V3::new(20.0, 15.0, 4.0);

fn mirror(points: &[(f32, f32)], side: f32) -> Vec<(f32, f32)> {
    points.iter().map(|&(x, y)| (x, y * side)).collect()
}

pub(crate) fn build_mesh() -> Mesh {
    let mut mesh = Mesh::default();
    // Keel and deck: a long wedge, much narrower than the Tank.
    extruded_plate(
        &mut mesh,
        &[(13.0, 0.0), (7.0, 8.0), (-9.0, 10.0), (-17.0, 5.0), (-17.0, -5.0), (-9.0, -10.0), (7.0, -8.0)],
        -4.0,
        3.0,
        Material::Shell,
        Material::Dark,
    );
    extruded_plate(
        &mut mesh,
        &[(10.0, 0.0), (4.0, 5.6), (-10.0, 6.4), (-14.0, 0.0), (-10.0, -6.4), (4.0, -5.6)],
        3.0,
        6.6,
        Material::ShellLight,
        Material::Dark,
    );
    for side in SIDES {
        // Layered flank armour.
        extruded_plate(
            &mut mesh,
            &mirror(&[(4.0, 8.0), (-3.0, 15.0), (-13.0, 13.0), (-10.0, 8.5)], side),
            -1.0,
            4.6,
            Material::ShellLight,
            Material::Dark,
        );
        tapered_rod(
            &mut mesh,
            V3::new(3.0, side * 9.0, 4.8),
            V3::new(-10.0, side * 12.0, 4.8),
            0.7,
            0.5,
            6,
            Material::Glow,
        );
        // Thruster pods.
        tapered_rod(&mut mesh, V3::new(-10.0, side * 6.5, 0.0), V3::new(-20.0, side * 7.5, 0.0), 3.4, 2.6, 10, Material::Dark);
        mesh.torus_x(V3::new(-20.0, side * 7.5, 0.0), 2.6, 0.7, Material::Accent);
    }
    // Generator: collar and dome, with a swept fin behind.
    mesh.cylinder_z(V3::new(-3.0, 0.0, 0.0), 4.6, 6.0, 9.0, 12, Material::Dark);
    mesh.ellipsoid(V3::new(-3.0, 0.0, 9.6), V3::new(3.6, 3.6, 3.4), 12, 8, Material::Core);
    extruded_xz_plate(
        &mut mesh,
        &[(-8.0, 5.0), (-13.0, 17.0), (-17.0, 17.0), (-15.0, 5.0)],
        -1.1,
        1.1,
        Material::ShellLight,
        Material::Shell,
        Material::Accent,
    );
    // Underside lift emitter.
    mesh.torus(V3::new(-2.0, 0.0, -5.4), 4.4, 0.8, 16, 6, 2, Material::Glow);
    mesh
}

/// Arms, projector heads and the lens: they answer to the shield's state.
pub(crate) fn animated_parts(a: &EnemyAnim<'_>) -> Mesh {
    let mut mesh = Mesh::default();
    // `support_pulse` carries the shield's charge and `tank_push` the planted stance.
    let charge = a.support_pulse.clamp(0.0, 1.0);
    let up = if charge > 0.0 { 1.0 } else { 0.0 };
    let brace = a.tank_push.clamp(0.0, 1.0) * 2.4;
    let lunge = if a.is_active { 3.5 } else { -a.windup.clamp(0.0, 1.0) * 3.0 };
    let clock = if a.reduce_motion { 0.0 } else { a.time + a.seed };
    let bob = (clock * 3.1).sin() * 0.5;
    let droop = (1.0 - up) * 7.0;
    for side in SIDES {
        let root = V3::new(1.0, side * 8.0, 1.0);
        let elbow = V3::new(9.0 + lunge * 0.5, side * (17.0 + brace - droop * 0.4), 2.0 + bob - droop * 0.5);
        let tip = V3::new(TIP.x + lunge - droop * 0.6, side * (TIP.y + brace - droop * 0.5), TIP.z + bob - droop);
        tapered_rod(&mut mesh, root, elbow, 2.6, 2.1, 7, Material::ShellLight);
        tapered_rod(&mut mesh, elbow, tip, 2.1, 1.5, 7, Material::Shell);
        mesh.ellipsoid(elbow, V3::new(2.6, 2.6, 2.4), 8, 5, Material::Dark);
        // Upright emitter blade at the arm's end.
        tapered_rod(&mut mesh, tip + V3::new(0.0, 0.0, -5.0), tip + V3::new(1.2, 0.0, 9.0), 2.0, 0.8, 6, Material::ShellLight);
        let glow = if up > 0.0 { Material::Glow } else { Material::Dark };
        mesh.ellipsoid(tip + V3::new(1.6, 0.0, 9.6), V3::new(1.6, 1.6, 1.8), 8, 5, glow);
    }
    // Projector lens on the nose.
    let lens = V3::new(14.0 + lunge, 0.0, 3.5 + bob * 0.5);
    mesh.torus_x(lens, 4.2, 1.3, Material::Accent);
    let r = 1.6 + charge * 1.6;
    let core = if up > 0.0 { Material::Eye } else { Material::Dark };
    mesh.ellipsoid(lens, V3::new(r * 0.8, r, r), 10, 7, core);
    mesh
}
